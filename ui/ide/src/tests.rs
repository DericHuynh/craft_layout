use super::*;
use std::fs;
use view::Tag;
fn open() -> (tempfile::TempDir, Harness) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("src/main.rs"),
        "fn main() {\n    println!(\"Hello\");\n}\n",
    )
    .unwrap();
    fs::write(root.join("notes.md"), "# Welcome\n").unwrap();
    let app = Harness::rx(1160., 760., move |cx| {
        app(cx, root, Some("src/main.rs".into()))
    });
    (dir, app)
}
fn ctrl(app: &mut Harness, c: char) {
    app.press_with(Key::Char(c), Modifiers::primary());
}
#[test]
fn editor_tabs_save_and_undo() {
    let (dir, mut a) = open();
    assert_eq!(a.text_input_state().unwrap().selection, (0, 0));
    a.type_text("// hello\n");
    a.click("@notes.md");
    assert_eq!(a.text_input_state().unwrap().text, "# Welcome\n");
    a.click(Tag::Tab(1));
    assert!(a.text_input_state().unwrap().text.starts_with("// hello"));
    ctrl(&mut a, 's');
    assert!(
        fs::read_to_string(dir.path().join("src/main.rs"))
            .unwrap()
            .starts_with("// hello")
    );
    ctrl(&mut a, 'z');
    assert!(!a.text_input_state().unwrap().text.starts_with("// hello\n"));
}
#[test]
fn guarded_writes() {
    let d = tempfile::tempdir().unwrap();
    let p = Path::new("src/file.txt");
    project::save(d.path(), p, None, "hello").unwrap();
    assert!(project::save(d.path(), p, None, "new").is_err());
    assert!(project::save(d.path(), p, Some("other"), "new").is_err());
    assert_eq!(project::read(d.path(), p).unwrap(), "hello");
    assert!(project::save(d.path(), Path::new("../escape"), None, "x").is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(d.path(), d.path().join("link")).unwrap();
        assert!(project::save(d.path(), Path::new("link/x"), None, "x").is_err());
    }
}
#[test]
fn split_is_shared_and_follows_resize() {
    let (_, mut a) = open();
    let initial = a.bounds(Tag::Editor(1, 0));
    a.click(Tag::Split);
    assert!(a.bounds(Tag::Editor(1, 1)).width < initial.width * 0.6);
    a.type_text("shared");
    a.click(Tag::Split);
    assert!(a.text_input_state().unwrap().text.starts_with("shared"));
    a.resize(960., 530.);
    assert!(a.bounds(Tag::Editor(1, 0)).height < initial.height);
}
#[test]
fn go_to_line_replace_and_close() {
    let (d, mut a) = open();
    ctrl(&mut a, 'g');
    a.type_text("2:5").press(Key::Enter);
    assert_eq!(a.text_input_state().unwrap().selection, (16, 16));
    ctrl(&mut a, 'f');
    a.type_text("Hello").press(Key::Enter);
    let state = a.text_input_state().unwrap();
    assert_eq!(&state.text[state.selection.0..state.selection.1], "Hello");
    a.type_text("Craft");
    ctrl(&mut a, 'w');
    assert!(a.exists("Save changes before closing?"));
    a.click("@Save");
    assert!(
        fs::read_to_string(d.path().join("src/main.rs"))
            .unwrap()
            .contains("Craft")
    );
}
#[test]
fn render() {
    env::set(env::FontSource, Some(craft_ui::text::system_font_source));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut a = Harness::rx(1260., 810., move |cx| {
        app(cx, root, Some("src/main.rs".into()))
    });
    if let Ok(dir) = std::env::var("CRAFT_SHOTS") {
        a.save_svg(format!("{dir}/ide.svg"));
        a.click(Tag::Commands).save_svg(format!("{dir}/picker.svg"));
        a.press(Key::Escape)
            .click(Tag::Split)
            .click("project.rs")
            .save_svg(format!("{dir}/split.svg"));
    }
    let b = a.bounds(Tag::Editor(1, 0));
    assert!(b.height > 620., "{b:?}");
}

fn wait_for(app: &mut Harness, ready: impl Fn(&mut Harness) -> bool) {
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(15));
        app.advance(16.);
        if ready(app) {
            return;
        }
    }
    panic!("Timed out. {}", app.text(Tag::Status))
}
fn shift(app: &mut Harness, c: char) {
    app.press_with(
        Key::Char(c),
        Modifiers {
            shift: true,
            ..Modifiers::primary()
        },
    );
}
#[test]
fn replace_command_can_be_undone() {
    let (_d, mut a) = open();
    ctrl(&mut a, 'f');
    a.type_text("Hello")
        .press(Key::Tab)
        .type_text("Craft")
        .click("@All");
    a.press(Key::Escape);
    assert!(a.text_input_state().unwrap().text.contains("Craft"));
    ctrl(&mut a, 'z');
    assert!(a.text_input_state().unwrap().text.contains("Hello"));
}
#[test]
fn open_create_and_save() {
    let (dir, mut a) = open();
    ctrl(&mut a, 'n');
    a.type_text("example.rs")
        .press(Key::Enter)
        .type_text("fn sample() {}");
    ctrl(&mut a, 's');
    assert_eq!(
        fs::read_to_string(dir.path().join("example.rs")).unwrap(),
        "fn sample() {}"
    );
    shift(&mut a, 'f');
    a.type_text("Welcome");
    wait_for(&mut a, |a| a.exists("notes.md:1"));
    a.press(Key::Enter);
    assert_eq!(a.text_input_state().unwrap().text, "# Welcome\n");
}
#[test]
fn file_picker_and_symbols() {
    let (_d, mut a) = open();
    ctrl(&mut a, 'p');
    a.type_text("notes");
    wait_for(&mut a, |a| !a.text(Tag::Status).contains("Searching"));
    a.press(Key::Enter);
    assert_eq!(a.text_input_state().unwrap().text, "# Welcome\n");
    a.click(Tag::Tab(1));
    shift(&mut a, 'o');
    a.type_text("main").press(Key::Enter);
    assert_eq!(a.text_input_state().unwrap().selection, (0, 0));
}
#[test]
#[cfg(unix)]
fn interactive_shell() {
    let (_d, mut a) = open();
    ctrl(&mut a, '`');
    wait_for(&mut a, |a| a.is_focused(Tag::Term));
    for c in "echo $((2+3))".chars() {
        a.press(if c == ' ' { Key::Space } else { Key::Char(c) });
    }
    a.press(Key::Enter);
    wait_for(&mut a, |a| a.text(Tag::Term).contains("\n5"));
    a.click("@Close panel");
    assert!(!a.exists(Tag::Term));
    assert!(a.text_input_state().is_some());
    ctrl(&mut a, '`');
    wait_for(&mut a, |a| a.is_focused(Tag::Term));
    assert!(a.text(Tag::Term).contains("\n5"));
}
#[test]
#[ignore = "requires a test profile with trusted Prettier and Sort Lines"]
fn palette_extension_and_undo() {
    assert_test_profile();
    let (_d, mut a) = open();
    ctrl(&mut a, 'a');
    a.type_text("third\nfirst\nsecond");
    ctrl(&mut a, 'a');
    shift(&mut a, 'x');
    a.click("@Enable for this project…")
        .click("@Trust and enable");
    a.type_text("Sort Lines");
    if let Ok(dir) = std::env::var("CRAFT_SHOTS") {
        a.save_svg(format!("{dir}/extensions.svg"));
    }
    a.press(Key::Enter);
    wait_for(&mut a, |a| {
        a.text(Tag::Status).contains("Finished sortLines.")
    });
    assert_eq!(a.text_input_state().unwrap().text, "first\nsecond\nthird");
    ctrl(&mut a, 'z');
    assert_eq!(a.text_input_state().unwrap().text, "third\nfirst\nsecond");
}

#[test]
fn welcome_shortcuts_and_auto_indent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let mut a = Harness::rx(920., 600., move |cx| app(cx, root, None));
    ctrl(&mut a, 'n');
    assert!(a.is_focused(Tag::Picker));
    a.type_text("src/example.rs")
        .press(Key::Enter)
        .type_text("fn main() {")
        .press(Key::Enter)
        .type_text("let x = 2;");
    assert_eq!(
        a.text_input_state().unwrap().text,
        "fn main() {\n    let x = 2;"
    );
    ctrl(&mut a, 's');
    assert_eq!(
        fs::read_to_string(dir.path().join("src/example.rs")).unwrap(),
        "fn main() {\n    let x = 2;"
    );
}
#[test]
fn git_status_and_staging_in_a_subfolder() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    project::git(root, &["init", "-q"], None).unwrap();
    fs::create_dir(root.join("nested")).unwrap();
    let p = Path::new("file with space.rs");
    let sub = root.join("nested");
    fs::write(sub.join(p), "let value = 1;").unwrap();
    let status = |state: &str| {
        assert_eq!(
            project::status(&sub).unwrap().changes,
            vec![(state.to_string(), p.to_path_buf())]
        )
    };
    status("??");
    project::git(&sub, &["add"], Some(p)).unwrap();
    status("A ");
    project::git(&sub, &["reset", "-q"], Some(p)).unwrap();
    status("??")
}
#[test]
fn line_ending_and_unicode_offsets() {
    let source = "fn f() {\r\n    // 🦀\r\n}";
    let pos = project::offset(source, 1, 8);
    assert_eq!(project::location(source, pos), (1, 8));
    assert_eq!(&source[..pos], "fn f() {\r\n    // 🦀");
}

#[test]
fn project_search_skips_outdated_work() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("sample"), "match").unwrap();
    let open = vec![("untitled".into(), "match".into())];
    assert!(project::search(dir.path(), "match", open.clone(), || true).is_empty());
    assert_eq!(
        project::search(dir.path(), "match", open, || false).len(),
        2
    );
}

fn assert_test_profile() {
    std::env::var_os("CRAFT_IDE_DATA").expect("use an isolated test profile");
    let installed = extensions::list().unwrap();
    assert_eq!(installed.len(), 2);
    for id in ["Tyriar.sort-lines", "esbenp.prettier-vscode"] {
        assert!(installed.iter().any(|ext| ext.id.eq_ignore_ascii_case(id)));
    }
}
#[test]
#[ignore = "requires a test profile with trusted Prettier and Sort Lines"]
fn prettier_shortcut_save_and_undo() {
    assert_test_profile();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let sample = "const x={key:42}";
    fs::write(root.join("index.js"), sample).unwrap();
    let mut a = Harness::rx(1110., 710., move |cx| {
        app(cx, root, Some("index.js".into()))
    });
    shift(&mut a, 'x');
    a.click("@Enable for this project…")
        .click("@Trust and enable")
        .press(Key::Escape);
    shift(&mut a, 'i');
    wait_for(&mut a, |a| {
        a.text(Tag::Status).contains("Finished document formatting")
    });
    ctrl(&mut a, 's');
    assert_eq!(
        fs::read_to_string(dir.path().join("index.js")).unwrap(),
        "const x = { key: 42 };\n"
    );
    ctrl(&mut a, 'z');
    assert_eq!(a.text_input_state().unwrap().text, sample);
}

#[test]
fn fast_enter_waits_for_latest_picker_result() {
    let (_d, mut a) = open();
    ctrl(&mut a, 'p');
    a.type_text("notes").press(Key::Enter);
    wait_for(&mut a, |a| a.exists(Tag::Tab(2)));
    assert_eq!(a.text_input_state().unwrap().text, "# Welcome\n");
}

#[test]
fn closing_a_split_document_drops_its_edits_before_reopening() {
    let (_dir, mut a) = open();
    a.click(Tag::Split).type_text("// unsaved");
    ctrl(&mut a, 'w');
    a.click("@Discard");
    assert!(!a.exists(Tag::Editor(1, 0)));
    assert!(!a.exists(Tag::Editor(1, 1)));
    a.click("@main.rs");
    assert!(a.exists(Tag::Editor(2, 0)));
    assert!(a.text_input_state().unwrap().text.starts_with("fn main()"));
}

#[test]
fn selecting_another_tab_preserves_each_buffers_selection() {
    let (_dir, mut a) = open();
    ctrl(&mut a, 'g');
    a.type_text("2:5").press(Key::Enter);
    a.click("@notes.md");
    ctrl(&mut a, 'a');
    a.click(Tag::Tab(1));
    assert_eq!(a.text_input_state().unwrap().selection, (16, 16));
    a.click(Tag::Tab(2));
    assert_eq!(a.text_input_state().unwrap().selection, (0, 10));
}

#[test]
fn palette_scrolls_to_selection_and_resets_after_filtering() {
    let (_dir, mut a) = open();
    a.click(Tag::Commands);
    let last = "Extensions · manage VSIX packages";
    let viewport = a.bounds(Tag::Results);
    assert!(
        viewport.height >= 280. && viewport.height <= 316.,
        "{viewport:?}"
    );
    assert!(!a.exists(last));
    a.press(Key::Up);
    let selected = a.bounds(last);
    assert!(
        selected.y >= viewport.y
            && selected.y + selected.height <= viewport.y + viewport.height + 0.5,
        "{selected:?} outside {viewport:?}"
    );
    a.press(Key::Down);
    assert!(a.exists("Go to file"));
    assert!(!a.exists(last));
    a.scroll(Tag::Results, 1000.);
    assert!(a.exists(last));
    a.type_text("format document");
    assert!(a.exists("Format document"));
    assert!(!a.exists(last));
    assert!(a.bounds(Tag::Results).height <= 32.);
    a.press(Key::Escape);
    assert!(a.text_input_state().unwrap().text.starts_with("fn main"));
}

#[test]
fn filled_pane_paints_the_measured_viewport_and_restores_after_switching() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let source: String = (0..2000)
        .map(|n| format!("pub fn value_{n}() -> usize {{ {n} }}\n"))
        .collect();
    fs::write(root.join("lib.rs"), &source).unwrap();
    fs::write(root.join("notes.md"), "# Notes").unwrap();
    let mut a = Harness::rx(1160., 760., move |cx| app(cx, root, Some("lib.rs".into())));
    let id = Tag::Editor(1, 0);
    let initial = a.paint_of(id).glyphs.len();
    assert!(
        initial > 600 && initial < source.len() / 10,
        "{initial} glyphs"
    );
    a.resize(1160., 410.);
    assert!(a.paint_of(id).glyphs.len() < initial);
    a.resize(1160., 760.).click("@notes.md").click(Tag::Tab(1));
    assert_eq!(a.paint_of(id).glyphs.len(), initial);
    assert_eq!(a.text_input_state().unwrap().text, source);
}

#[test]
fn git_badge_does_not_change_the_file_button_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    project::git(&root, &["init", "-q"], None).unwrap();
    fs::write(root.join("notes.md"), "# Untracked").unwrap();
    let mut a = Harness::rx(1160., 760., move |cx| app(cx, root, None));
    wait_for(&mut a, |a| {
        a.accessibility()
            .iter()
            .any(|node| node.name == "notes.md" && node.description == "Untracked")
    });
    a.click("@notes.md");
    assert_eq!(a.text_input_state().unwrap().text, "# Untracked");
}

#[test]
fn file_picker_bounds_ranking_and_discards_partial_results() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for i in 0..380 {
        fs::write(root.join(format!("{}file-{i}.rs", "z".repeat(i % 13))), "").unwrap();
    }
    for q in ["", "fl", "file-3"] {
        let mut expected = project::files(root)
            .filter_map(|p| Some((project::fuzzy(&p.to_string_lossy(), q)?, p)))
            .collect::<Vec<_>>();
        expected.sort();
        let top = expected
            .into_iter()
            .take(150)
            .map(|(_, p)| p)
            .collect::<Vec<_>>();
        assert_eq!(project::matching_files(root, q, || false), top);
    }
    let checks = std::cell::Cell::new(0);
    let cancelled = || {
        checks.set(checks.get() + 1);
        checks.get() >= 8
    };
    assert!(project::matching_files(root, "", cancelled).is_empty());
    assert!(checks.get() <= 10);
    checks.set(0);
    let open = [("unsaved".into(), "hit\n".into()); 1];
    assert!(project::search(root, "hit", &open, cancelled).is_empty());
    assert!(checks.get() <= 10);
}

#[test]
fn palette_reopen_starts_one_search_and_only_accepts_the_latest_request() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    fs::write(root.join("main.rs"), "fn main() {}").unwrap();
    fs::write(root.join("notes.md"), "# Welcome\n").unwrap();
    let observed = std::rc::Rc::new(RefCell::new(None));
    let capture = observed.clone();
    let mut a = Harness::rx(1160., 760., move |cx| {
        let s = Studio::new(cx, root);
        s.dispatch(cx, Cmd::Open("main.rs".into()));
        *capture.borrow_mut() = Some(s.job.clone());
        view::workspace(cx, s)
    });
    let generation = || observed.borrow().as_ref().unwrap().load(Ordering::Relaxed);
    shift(&mut a, 'f');
    a.type_text("main").press(Key::Escape);
    let before = generation();
    ctrl(&mut a, 'p');
    assert_eq!(
        generation(),
        before + 1,
        "clearing the old query should not launch a second worker"
    );
    a.type_text("main").press(Key::Escape);
    ctrl(&mut a, 'p');
    a.type_text("notes.md").press(Key::Enter);
    wait_for(&mut a, |a| a.exists(Tag::Editor(2, 0)));
    a.advance(32.);
    assert_eq!(a.text_input_state().unwrap().text, "# Welcome\n");
    ctrl(&mut a, 'p');
    let active = generation();
    drop(a);
    assert!(
        generation() > active,
        "dropping the workspace must stop outstanding walks"
    );
}

#[test]
fn lookup_cancels_on_caret_text_and_document_changes() {
    for change in ["caret", "text", "tab", "palette"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        fs::write(root.join("main.rs"), "fn main() {}").unwrap();
        fs::write(root.join("notes.md"), "notes").unwrap();
        let seen = std::rc::Rc::new(RefCell::new(None));
        let capture = seen.clone();
        let mut a = Harness::rx(1160., 760., move |cx| {
            let s = Studio::new(cx, root);
            let doc = s.open(cx, "main.rs".into(), false).unwrap();
            let first = s.start_lookup(cx, doc, "First".into());
            let current = s.start_lookup(cx, doc, "Second".into());
            assert!(first.cancelled());
            assert!(!s.finish_lookup(cx, &first));
            assert_eq!(cx[s.panels.note], "Second");
            *capture.borrow_mut() = Some(current);
            view::workspace(cx, s)
        });
        let cancelled = || seen.borrow().as_ref().unwrap().cancelled();
        assert!(!cancelled());
        match change {
            "caret" => {
                a.press(Key::Right);
            }
            "text" => {
                a.type_text("x");
            }
            "tab" => {
                a.click("@notes.md");
            }
            _ => {
                ctrl(&mut a, 'p');
            }
        }
        assert!(
            cancelled(),
            "{change} must invalidate the pending navigation"
        );
    }
}
