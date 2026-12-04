//! Messages as a schema (`REDESIGN.md` 3.10, fix 5): stamps that make a
//! translation stale when its English changes (layer 1), and lock files
//! with migrations recorded by themselves (layers 2 and 3).

use craft_ui::name::Message;
use craft_ui::strings::{Schema, lock, stale};

craft_ui::messages! {
    pub enum TaskMsg in task_msg_views {
        Title => "Tasks",
        DueOn { day: String } => "Due on {day}",
        Open(u32) => "{0} open",
    }
}

const TITLE: u32 = craft_ui::strings::stamp("Tasks", 0, &[]);
const OLD_DUE: u32 = craft_ui::strings::stamp("Due {date}", 1, &["date"]);

craft_ui::translations! { pub German for TaskMsg as "de" {
    #[from(TITLE)] TaskMsg::Title => "Aufgaben",
    #[from(OLD_DUE)] TaskMsg::DueOn { day: d } => "Fällig am {d}",
    TaskMsg::Open(a0) => "{a0} offen",
}}

#[test]
fn a_translation_made_from_older_english_is_stale() {
    assert_eq!(stale(&German), ["DueOn"], "the title's English is unchanged; Open has no stamp yet");
}

#[test]
fn a_schema_line_names_its_shape_its_english_and_its_stamp() {
    let due: &Schema = TaskMsg::schema().iter().find(|s| s.name == "DueOn").unwrap();
    assert_eq!(due.names, ["day"]);
    assert_eq!(due.line(), format!(r#"DueOn {{ day }} "Due on {{day}}" #{:08x}"#, due.stamp));
    assert_ne!(due.stamp, OLD_DUE);
}

#[test]
fn a_lock_file_catches_a_change_and_records_its_migration() {
    let dir = std::env::temp_dir().join(format!("craft_locks_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("TaskMsg.lock");
    let error = lock::check::<TaskMsg>(&path).unwrap_err();
    assert!(error.contains("no lock file"), "{error}");

    // Last release: `DueOn` was `Due`, with the same English and field;
    // `Open` said something else; `Gone` existed.
    let renamed = TaskMsg::schema().iter().find(|s| s.name == "DueOn").unwrap().line().replacen("DueOn", "Due", 1);
    let old = format!("# lock\nTitle \"Tasks\" #{TITLE:08x}\n{renamed}\nOpen(1) \"{{0}} open tasks\" #00000001\nGone \"Gone\" #00000002\n");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&path, old).unwrap();
    let error = lock::check::<TaskMsg>(&path).unwrap_err();
    assert!(error.contains("rename Due -> DueOn") && error.contains("reword Open") && error.contains("delete Gone"), "{error}");

    // SAFETY: the only test in this binary that reads the environment.
    unsafe { std::env::set_var("CRAFT_UPDATE_LOCKS", "1") };
    lock::check::<TaskMsg>(&path).unwrap();
    unsafe { std::env::remove_var("CRAFT_UPDATE_LOCKS") };
    assert_eq!(std::fs::read_to_string(&path).unwrap(), lock::text::<TaskMsg>());
    let migrations = std::fs::read_to_string(dir.join("TaskMsg.lock.migrations")).unwrap();
    assert_eq!(migrations, "# version 1\nrename Due -> DueOn\ndelete Gone\nreword Open\n");
    lock::check::<TaskMsg>(&path).unwrap();

    // A translator reviews DueOn: its stamp is written again.
    let file = dir.join("de.rs");
    std::fs::write(&file, "craft_ui::translations! { pub German for TaskMsg as \"de\" {\n    #[from(0x00000000)] TaskMsg::DueOn { day: d } => \"Fällig am {d}\",\n    TaskMsg::Open(a0) => \"{a0} offen\",\n}}\n").unwrap();
    assert_eq!(lock::stamp_file::<TaskMsg>(&file, "TaskMsg", Some(&["DueOn"])).unwrap(), 1);
    let stamped = std::fs::read_to_string(&file).unwrap();
    let due = TaskMsg::schema().iter().find(|s| s.name == "DueOn").unwrap().stamp;
    assert!(stamped.contains(&format!("    #[from(0x{due:08x})] TaskMsg::DueOn {{ day: d }}")), "{stamped}");
    assert!(stamped.contains("    TaskMsg::Open(a0) =>"), "not reviewed, not stamped: {stamped}");
    let _ = std::fs::remove_dir_all(&dir);
}
