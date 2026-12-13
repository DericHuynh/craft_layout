//! Phase K's last gate (`docs/history/STYLING.md` §5): an app whose translations are
//! resource files builds and speaks them, and a resource file that is
//! missing a message or one of its texts, names one that does not exist,
//! uses an argument a message does not have, or does not parse fails the
//! build.
//!
//! Each case builds `tests/fixture` with cargo, in its own target
//! directory under this crate's (kept between runs).

use std::path::Path;
use std::process::{Command, Output};

fn fixture(german: &str) -> Output {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--manifest-path"])
        .arg(root.join("tests/fixture/Cargo.toml"))
        .env("CARGO_TARGET_DIR", root.join("target/fixture"))
        .env("STRINGS_FIXTURE", german)
        .output()
        .expect("cargo runs")
}

/// One test: the cases share a target directory, and cargo locks it.
#[test]
fn resource_files_build_or_fail_the_build() {
    let built = fixture("de.ftl");
    let (out, err) = (String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));
    assert!(built.status.success(), "the complete resources build:\n{err}");
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        [
            // A term in its dative form, written in when the file was compiled.
            "Aufgaben in der Liste",
            "Fällig morgen",
            "1 offene Aufgabe | 2 offene Aufgaben",
            "Ana hat 3 Aufgaben",
            "1 otwarte zadanie | 2 otwarte zadania | 5 otwartych zadań | 22 otwarte zadania",
            "Pendenzen | 3 archivieren",
            "de-CH de",
            "Move 3 finished tasks to the archive | A",
            "3 erledigte Aufgaben ins Archiv verschieben | A",
            "Przenieś 1 ukończone zadanie do archiwum | Przenieś 3 ukończone zadania do archiwum | Przenieś 5 ukończonych zadań do archiwum",
            "3 erledigte Aufgaben ins Archiv verschieben | -",
        ]
    );

    // A message the enum has and the file lacks: the compiler's
    // exhaustiveness check, naming it.
    let missing = fixture("de_missing.ftl");
    let err = String::from_utf8_lossy(&missing.stderr);
    assert!(!missing.status.success(), "a missing message fails the build");
    assert!(err.contains("Archive") && err.contains("not covered"), "{err}");

    // An argument the message does not have: the generated assertion,
    // with the file and the line.
    let bad = fixture("de_bad_arg.ftl");
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(!bad.status.success(), "an argument the message lacks fails the build");
    assert!(err.contains("locales/de_bad_arg.ftl:3: `Due` has no argument $1"), "{err}");

    // A name the enum does not have.
    let unknown = fixture("de_unknown.ftl");
    let err = String::from_utf8_lossy(&unknown.stderr);
    assert!(!unknown.status.success(), "a message that does not exist fails the build");
    assert!(err.contains("there is no message `Removed`"), "{err}");

    // A text the message has and the file lacks, and one it does not have.
    let part = fixture("de_missing_part.ftl");
    let err = String::from_utf8_lossy(&part.stderr);
    assert!(!part.status.success(), "a missing tooltip fails the build");
    assert!(err.contains("locales/de_missing_part.ftl:12: `Archive` is missing its tooltip"), "{err}");
    let part = fixture("de_bad_part.ftl");
    let err = String::from_utf8_lossy(&part.stderr);
    assert!(!part.status.success(), "a tooltip the message lacks fails the build");
    assert!(err.contains("locales/de_bad_part.ftl:3: `Title` has no tooltip"), "{err}");

    // A file that does not parse: the build script, with the line.
    let syntax = fixture("de_syntax.ftl");
    let err = String::from_utf8_lossy(&syntax.stderr);
    assert!(!syntax.status.success(), "a file that does not parse fails the build");
    assert!(err.contains("locales/de_syntax.ftl:4:") && err.contains("default"), "{err}");
}
