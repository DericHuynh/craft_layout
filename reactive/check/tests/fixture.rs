//! cargo-craft over `fixture/`: every craft mistake there gets its note,
//! the plain `Vec` errors none, and the human output shows them as rustc
//! shows its own help.

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/fixture/Cargo.toml");
    let which: &[&str] = if args.contains(&"--bin") { &[] } else { &["--bins", "--keep-going"] };
    Command::new(env!("CARGO_BIN_EXE_cargo-craft")).arg("craft").arg("check").args(["--manifest-path", manifest, "--locked"]).args(which).args(args).output().expect("runs")
}

/// (binary, error code, the start of each craft note), from the JSON run.
fn notes() -> Vec<(String, String, Vec<String>)> {
    let output = run(&["--message-format=json"]);
    assert!(!output.status.success(), "the fixture fails to compile on purpose");
    let mut found = Vec::new();
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v["reason"] != "compiler-message" || v["target"]["name"].as_str() == Some("craft_ui") { continue; }
        let d = &v["message"];
        // A region error has no code: its message stands for one. cargo's
        // closing "could not compile" has no place in the source.
        let (Some(code), Some(bin)) = (d["code"]["code"].as_str().or(d["message"].as_str()), v["target"]["name"].as_str()) else { continue };
        if d["level"] != "error" || d["spans"].as_array().is_none_or(Vec::is_empty) { continue; }
        let craft: Vec<String> = d["children"].as_array().unwrap().iter().filter_map(|c| c["message"].as_str()).filter(|m| m.starts_with("craft: ")).map(String::from).collect();
        if !craft.is_empty() { assert!(d["rendered"].as_str().unwrap().contains(&format!("= help: {}", craft[0])), "rendered carries the note"); }
        found.push((bin.to_string(), code.to_string(), craft));
    }
    found.sort();
    found
}

#[test]
fn every_mistake_is_explained_and_nothing_else() {
    let found = notes();
    let expect: &[(&str, &str, &[&str])] = &[
        ("cell_writes_page", "lifetime may not live long enough", &["craft: a cell built with `view` can't use the page's own cells", "`c.cell(name, move |TableCell { cx, entry, row }| ..)`"]),
        ("handle_escapes_root", "E0521", &["craft: a handle from `fresh` cannot outlive its root or child scope"]),
        ("plain_vec", "E0499", &[]),
        ("plain_vec", "E0596", &[]),
        ("read_while_writing", "E0502", &["craft: `&cx[x]` keeps all of `cx` borrowed"]),
        ("scope_handle_escapes", "E0521", &["craft: a handle from `fresh` cannot outlive its root or child scope"]),
        ("shared_handler", "lifetime may not live long enough", &["craft: `|cx: &mut Ui|` in a `let` is a closure for any scope", "`|cx: &mut Ui<'b>|`"]),
        ("shared_handler_in_branch", "lifetime may not live long enough", &["Move `count` and the closure into a `#[view]` function of their own"]),
        ("two_cells", "E0499", &["craft: `cx[..]` borrows all of `cx`, so two handles"]),
        ("two_fields", "E0499", &["craft: `cx[..]` borrows all of `cx`, so two fields", "cx.fields(settings)"]),
        ("ui_handler", "E0499", &["craft: `cx[..]` borrows all of `cx`, so two handles"]),
        ("ui_handler", "E0499", &["craft: `cx[..]` borrows all of `cx`, so two handles"]),
        ("ui_handler", "E0596", &["craft: a rule (`derive`"]),
        ("write_derived", "E0594", &["craft: `d` is read-only"]),
        ("write_in_rule", "E0596", &["craft: a rule (`derive`"]),
        ("write_in_rule", "E0596", &["craft: a rule (`derive`"]),
        ("write_while_reading", "E0502", &["craft: `&mut cx[x]` keeps all of `cx` borrowed"]),
    ];
    assert_eq!(found.len(), expect.len(), "errors found: {found:#?}");
    for ((bin, code, craft), (ebin, ecode, eparts)) in found.iter().zip(expect) {
        assert_eq!((bin.as_str(), code.as_str()), (*ebin, *ecode), "{found:#?}");
        if eparts.is_empty() {
            assert!(craft.is_empty(), "{bin} {code}: no note expected, got {craft:?}");
        } else {
            assert_eq!(craft.len(), 1, "{bin} {code}: one note, got {craft:?}");
            for part in *eparts { assert!(craft[0].contains(part), "{bin} {code}: {:?} lacks {part:?}", craft[0]); }
        }
    }
}

#[test]
fn human_output_shows_notes_as_rustc_help() {
    let output = run(&["--bin", "two_cells", "--color=never"]);
    assert_eq!(output.status.code(), Some(101), "cargo's status passes through");
    let err = String::from_utf8(output.stderr).unwrap();
    let at = err.find("error[E0499]").expect("the error");
    let block = &err[at..];
    let block = &block[..block.find("\n\n").unwrap_or(block.len())];
    // An empty gutter line, then the note at the gutter's width, as rustc's own.
    let lines: Vec<&str> = block.lines().collect();
    let help = lines.iter().position(|l| l.trim_start().starts_with("= help: craft: `cx[..]` borrows all of `cx`")).expect(block);
    let gutter = lines[help].len() - lines[help].trim_start().len();
    assert_eq!(lines[help - 1], format!("{}|", " ".repeat(gutter)), "{block}");
    assert!(lines[help - 2].ends_with("first borrow later used here"), "{block}");
}
