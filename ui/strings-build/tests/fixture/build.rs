//! Compiles the fixture's resources. `STRINGS_FIXTURE` names the German
//! file, so the gate test can swap in the broken ones.
use craft_ui_strings::{Resource, build};

fn main() {
    println!("cargo:rerun-if-env-changed=STRINGS_FIXTURE");
    let german = std::env::var("STRINGS_FIXTURE").unwrap_or_else(|_| "de.ftl".into());
    build(
        &[
            Resource::new(format!("locales/{german}"), "de", "crate::TaskMsg", "crate::task_msg_views", "German"),
            Resource::new("locales/pl.ftl", "pl", "crate::TaskMsg", "crate::task_msg_views", "Polish"),
            Resource::new("locales/de_ch.ftl", "de-CH", "crate::TaskMsg", "crate::task_msg_views", "SwissGerman").partial(),
        ],
        "strings.rs",
    );
}
