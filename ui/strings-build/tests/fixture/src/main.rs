//! An app whose translations are resource files: prints a few messages in
//! each language, for `tests/build_gate.rs` to read.
use craft_ui::intl::{Catalog, Language};
use craft_ui::language;
use craft_ui::name::Message;
use craft_ui::strings::{MessagePart, Strings, strip_isolates};

craft_ui::messages! {
    /// What a task list says.
    pub enum TaskMsg in task_msg_views {
        Title => "Tasks",
        Due(String) => "Due {0}",
        Open(u32) => "{0} open",
        Assigned(String, u32) => "{0} has {1}",
        Archive(u32) => "Archive {0}" { Tooltip: "Move {0} finished tasks to the archive", AccessKey: "A" },
    }
}

include!(concat!(env!("OUT_DIR"), "/strings.rs"));

fn show(strings: &impl Strings<TaskMsg>, message: TaskMsg) -> String {
    strip_isolates(&strings.text(&message)).0
}

fn main() {
    println!("{}", show(&German, TaskMsg::Title));
    println!("{}", show(&German, TaskMsg::Due("morgen".into())));
    println!("{}", [1, 2].map(|n| show(&German, TaskMsg::Open(n))).join(" | "));
    println!("{}", show(&German, TaskMsg::Assigned("Ana".into(), 3)));
    println!("{}", [1, 2, 5, 22].map(|n| show(&Polish, TaskMsg::Open(n))).join(" | "));
    // Swiss German holds one message; German answers the rest.
    let chain = Catalog::<TaskMsg>::new().with(language!("de"), German).with(language!("de-CH"), SwissGerman).negotiate(&[language!("de-CH")]);
    println!("{} | {}", show(&chain, TaskMsg::Title), show(&chain, TaskMsg::Archive(3)));
    println!("{}", chain.languages().map(Language::tag).collect::<Vec<_>>().join(" "));
    // A message's other texts: English from the enum, German and Polish from
    // their files (a plural inside the Polish tooltip), and through the chain.
    let part = |text: Option<String>| text.map(|text| strip_isolates(&text).0).unwrap_or_else(|| "-".into());
    println!("{} | {}", part(TaskMsg::Archive(3).english_part(MessagePart::Tooltip)), part(TaskMsg::Archive(3).english_part(MessagePart::AccessKey)));
    println!("{} | {}", part(German.part(&TaskMsg::Archive(3), MessagePart::Tooltip)), part(German.part(&TaskMsg::Archive(3), MessagePart::AccessKey)));
    println!("{}", [1, 3, 5].map(|n| part(Polish.part(&TaskMsg::Archive(n), MessagePart::Tooltip))).join(" | "));
    println!("{} | {}", part(chain.part(&TaskMsg::Archive(3), MessagePart::Tooltip)), part(chain.part(&TaskMsg::Title, MessagePart::Tooltip)));
}
