//! Translations loaded at run time (`ui/docs/design/REDESIGN.md` 3.10, fix 1) and
//! migrated as they load (fix 5, layer 4).

use craft_ui::prelude::*;
use craft_ui::strings::{Catalog, MessagePart, Strings, strip_isolates};

#[messages]
pub enum TaskMsg {
    #[text("Tasks")] Title,
    /// When a task is due: shown beside it.
    #[text("Due on {day}")] DueOn { day: String },
    #[text("{0} tasks left")] Open(u32),
    #[text("Save", Tooltip = "Save the document")] Save,
}

fn shown(catalog: &Catalog<TaskMsg>, message: &TaskMsg) -> String { strip_isolates(&catalog.text(message)).0 }

#[test]
fn a_catalog_loads_what_the_binary_has_and_reports_the_rest() {
    let catalog = Catalog::<TaskMsg>::load("# catalog TaskMsg de version 3\nTitle = Aufgaben\nDueOn = Fällig am {day}\nOpen = {0 -> one: Noch eine Aufgabe; other: Noch {0} Aufgaben}\nSave = Speichern\nSave.tooltip = Das {{Dokument}} speichern\nGone = Weg\nTitle.tooltip = {nope}\n");
    assert_eq!(catalog.version(), 3);
    assert_eq!(shown(&catalog, &TaskMsg::Title), "Aufgaben");
    assert_eq!(shown(&catalog, &TaskMsg::DueOn { day: "3. Mai".into() }), "Fällig am 3. Mai");
    assert_eq!(shown(&catalog, &TaskMsg::Open(1)), "Noch eine Aufgabe");
    assert_eq!(shown(&catalog, &TaskMsg::Open(4)), "Noch 4 Aufgaben");
    assert_eq!(catalog.part(&TaskMsg::Save, MessagePart::Tooltip).as_deref(), Some("Das {Dokument} speichern"));
    assert_eq!(catalog.problems.len(), 2, "{:?}", catalog.problems);
    assert!(catalog.problems[0].contains("no message `Gone`") && catalog.problems[1].contains("names an argument"), "{:?}", catalog.problems);
}

#[test]
fn an_older_catalog_migrates_as_it_loads() {
    // Built at version 1, when `DueOn` was `Due` with a field `date`, and
    // `Archived` existed.
    let old = "# catalog TaskMsg de version 1\nDue = Fällig am {date}\nArchived = Archiviert\nTitle = Aufgaben\n";
    let migrations = "# version 1\nreword Title\n# version 2\nrename Due -> DueOn\nrename-field DueOn.date -> DueOn.day\ndelete Archived\n";
    // Without its migrations, the renamed message is unknown to the binary.
    assert!(Catalog::<TaskMsg>::load(old).problems.iter().any(|p| p.contains("no message `Due`")));
    let catalog = Catalog::<TaskMsg>::load_migrating(old, migrations);
    assert_eq!(catalog.version(), 2);
    assert_eq!(shown(&catalog, &TaskMsg::DueOn { day: "3. Mai".into() }), "Fällig am 3. Mai");
    assert_eq!(shown(&catalog, &TaskMsg::Title), "Aufgaben", "version 1's migration was already applied when it was built");
    assert!(catalog.problems.is_empty(), "{:?}", catalog.problems);
}

#[test]
fn a_loaded_catalog_installs_like_any_translation() {
    let app = Harness::rx(300.0, 100.0, |_| {
        let catalog = Catalog::<TaskMsg>::load("Title = Aufgaben\nOpen = Noch {0}\n");
        env::refine(env::Messages::<TaskMsg>::KEY, catalog, |_| column().child(label(TaskMsg::Title)).child(label(TaskMsg::Open(2))).child(label(TaskMsg::Save)))
    });
    assert_eq!(app.texts(), ["Aufgaben", "Noch 2", "Save"], "a message the catalog lacks falls back to English");
}

#[test]
fn a_vendor_gets_xliff_and_its_work_comes_back_as_a_catalog() {
    use craft_ui::strings::xliff;
    let started = Catalog::<TaskMsg>::load("# catalog TaskMsg de version 2\nTitle = Aufgaben\n");
    let sent = xliff::export(Some(&started), "de");
    assert!(sent.contains(r#"trgLang="de""#), "{sent}");
    assert!(sent.contains(r#"<unit id="Title">"#) && sent.contains("<source>Tasks</source><target>Aufgaben</target>"), "{sent}");
    assert!(sent.contains("<note>When a task is due: shown beside it.</note>"), "{sent}");
    assert!(sent.contains(r#"<unit id="Save.tooltip">"#) && sent.contains("<source>Save the document</source></segment>"), "{sent}");
    // The vendor fills the rest.
    let returned = sent
        .replace("<source>Due on {day}</source>", "<source>Due on {day}</source><target>Fällig am {day}</target>")
        .replace("<source>Save the document</source>", "<source>Save the document</source><target>Dokument &amp; Inhalt speichern</target>");
    let catalog = Catalog::<TaskMsg>::load(&xliff::import::<TaskMsg>(&returned, 2));
    assert!(catalog.problems.is_empty(), "{:?}", catalog.problems);
    assert_eq!(catalog.version(), 2);
    assert_eq!(shown(&catalog, &TaskMsg::DueOn { day: "3. Mai".into() }), "Fällig am 3. Mai");
    assert_eq!(catalog.part(&TaskMsg::Save, MessagePart::Tooltip).as_deref(), Some("Dokument & Inhalt speichern"));
}


/// Who an invitation came from.
#[messages]
pub enum Inviter {
    #[text("she")] She,
    #[text("he")] He,
    #[text("they")] They,
}

/// A message choosing by a case in its catalogs.
#[messages]
pub enum Invite {
    #[text("You were invited")] Invited { pronoun: Inviter },
}

#[test]
fn a_catalog_entry_chooses_by_an_argument_s_case() {
    use craft_ui::strings::{Catalog, Strings, strip_isolates};
    let catalog: Catalog<Invite> = Catalog::load("Invited = {pronoun -> she: Sie hat dich eingeladen; first_time: Willkommen; other: Du wurdest eingeladen}\n");
    assert!(catalog.problems.is_empty(), "{:?}", catalog.problems);
    let text = |pronoun| strip_isolates(&catalog.text(&Invite::Invited { pronoun })).0;
    assert_eq!(text(Inviter::She), "Sie hat dich eingeladen");
    assert_eq!(text(Inviter::He), "Du wurdest eingeladen");
}

#[test]
fn an_embedded_bundle_selects_the_family_and_unescapes_only_template_text() {
    let source = r"# catalog Other ar version 1
Title = آخر
# catalog TaskMsg ar version 2
Title = مهام\nاليوم
DueOn = {day}\s
# catalog TaskMsg es version 1
Title = Tareas";
    let catalog = Catalog::<TaskMsg>::embedded(source, TaskMsg::NAMESPACE, "ar");
    assert!(catalog.problems.is_empty());
    assert_eq!(catalog.language(), Some("ar"));
    assert_eq!(catalog.version(), 2);
    assert_eq!(shown(&catalog, &TaskMsg::Title), "مهام\nاليوم");
    assert_eq!(shown(&catalog, &TaskMsg::DueOn { day: r"x\ny".into() }), "x\\ny ");
    assert!(!Catalog::<TaskMsg>::embedded(source, TaskMsg::NAMESPACE, "fr").problems.is_empty());
    assert!(!Catalog::<TaskMsg>::embedded(&format!("{source}\n{source}"), TaskMsg::NAMESPACE, "ar").problems.is_empty());
}
