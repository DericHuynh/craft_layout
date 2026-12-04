//! Messages with named arguments (`REDESIGN.md` 3.10, fix 3): a struct
//! variant names each argument, its templates say `{date}`, and its key
//! names them too.

use craft_ui::name::Message;
use craft_ui::prelude::*;

craft_ui::messages! {
    pub enum TaskMsg in task_msg_views {
        Title => "Tasks",
        /// When a task is due: shown beside it.
        Due { date: String } => "Due on {date}",
        Assigned { who: String, count: u32 } => "{who} has {count} tasks" { Tooltip: "Tasks for {who}" },
        Open(u32) => "{0} open",
    }
}

#[test]
fn a_struct_variant_fills_its_fields_by_name() {
    assert_eq!(TaskMsg::Due { date: "May 3".into() }.english(), "Due on May 3");
    let assigned = TaskMsg::Assigned { who: "Ana".into(), count: 2 };
    assert_eq!(assigned.english(), "Ana has 2 tasks");
    assert_eq!(craft_ui::strings::part(&assigned, craft_ui::strings::MessagePart::Tooltip).as_deref(), Some("Tasks for Ana"));
    assert_eq!(TaskMsg::Open(3).english(), "3 open", "tuple variants keep their positions");
}

#[test]
fn its_key_names_its_fields_and_reads_back() {
    let assigned = TaskMsg::Assigned { who: "Ana".into(), count: 2 };
    let key = assigned.encode();
    assert_eq!(key, r#"TaskMsg::Assigned { who: "Ana", count: 2 }"#);
    assert_eq!(TaskMsg::decode(&key), Some(assigned));
    assert_eq!(TaskMsg::decode("TaskMsg::Title"), Some(TaskMsg::Title));
    assert_eq!(TaskMsg::decode(r#"TaskMsg::Assigned { count: 2, who: "Ana" }"#), None, "fields in their declared order");
}

/// A translation reads a struct variant's arguments by name.
struct German;
impl Strings<TaskMsg> for German {
    fn text(&self, message: &TaskMsg) -> String {
        let template = match message {
            TaskMsg::Title => "Aufgaben",
            TaskMsg::Due { .. } => "Fällig am {date}",
            TaskMsg::Assigned { .. } => "{who} hat {count} Aufgaben",
            TaskMsg::Open(_) => "{0} offen",
            _ => return message.english(),
        };
        craft_ui::strings::strip_isolates(&craft_ui::strings::fill(template, &message.__args())).0
    }
}

#[test]
fn a_translation_moves_named_arguments_where_its_language_wants_them() {
    let app = Harness::rx(300.0, 100.0, |_| env::refine(env::Messages::<TaskMsg>::KEY, German, |_| column()
        .child(label(TaskMsg::Due { date: "3. Mai".into() }))
        .child(label(TaskMsg::Assigned { who: "Ana".into(), count: 2 }))
        .into()));
    assert_eq!(app.texts(), ["Fällig am 3. Mai", "Ana hat 2 Aufgaben"]);
}
