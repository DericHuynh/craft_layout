//! Exercise the host-facing password and editable paths through real controls.
use craft_ui::editing::{Autocapitalize, PasswordKind};
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, EditSession, Editable, Field, TextInput};
use craft_ui::web::WebApp;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Password,
    Reveal,
    Profile,
}
impl Names<kind::Id> for Ids {}

fn secret_field(new: bool) -> (WebApp, Rc<RefCell<String>>) {
    let output = Rc::new(RefCell::new(String::new()));
    let written = output.clone();
    let mut web = WebApp::rx(460.0, 320.0, move |cx| {
        let written = written.clone();
        let value = cx.input(String::new());
        let show = cx.input(false);
        let field = TextInput::new(value);
        let field = if new {
            field.new_password()
        } else {
            field.password()
        };
        let field = field
            .id(Ids::Password)
            .on_change(move |_, v| *written.borrow_mut() = v.clone())
            .revealed(move |cx| cx[show])
            .autocorrect(true)
            .spellcheck(true)
            .autocapitalize(Some(Autocapitalize::Words));
        column()
            .p_4()
            .gap_2()
            .child(Field::new(Text::untranslated("Password"), field))
            .child(
                Button::new(Text::untranslated("Reveal"))
                    .id(Ids::Reveal)
                    .pressed(move |cx| cx[show])
                    .on_click(move |cx| cx[show] = !cx[show]),
            )
            .into()
    });
    web.frame(16.0);
    web.harness().click(Ids::Password);
    (web, output)
}

#[test]
fn password_masks_graphemes_without_changing_platform_offsets() {
    let (mut web, output) = secret_field(false);
    let password = "x🔒e\u{301}あ";
    web.paste(password);
    web.frame(32.0);
    let state = web.text_input_state().unwrap();
    assert_eq!(state.password, Some(PasswordKind::Current));
    assert_eq!(state.selection, (6, 6));
    assert_eq!(state.text, "••••••");
    assert_eq!(web.harness().value(Ids::Password), "••••");
    assert_eq!(state.autocapitalize, Some(Autocapitalize::None));
    assert!(!state.autocorrect && !state.spellcheck);
    assert_eq!(*output.borrow(), password);
    assert!(web.select_text(1, 3));
    assert_eq!(web.copy_text(), None);
    assert_eq!(web.cut_text(), None);
    assert_eq!(*output.borrow(), password);
    assert!(web.replace_text(1, 3, "Q", None));
    assert_eq!(*output.borrow(), "xQe\u{301}あ");
    web.harness().press(Key::Right).press(Key::Backspace);
    assert_eq!(*output.borrow(), "xQあ");
    web.compose("とう");
    assert_eq!(web.text_input_state().unwrap().text, "•••••");
    assert!(!web.harness().texts().iter().any(|t| t.contains("とう")));
    web.commit("東");
    assert_eq!(*output.borrow(), "xQ東あ");
}

#[test]
fn reveal_still_protects_accessibility_clipboard_diagnostics_and_history() {
    let (mut web, output) = secret_field(true);
    let password = "PRIVATE88";
    web.paste(password);
    web.harness().click(Ids::Reveal);
    web.frame(32.0);
    let tree = web.harness().accessibility();
    assert!(
        tree.iter()
            .any(|n| n.password == Some(PasswordKind::New) && n.name == "Password")
    );
    assert!(
        tree.iter()
            .any(|n| n.name == "Reveal" && n.checked == Some(true))
    );
    assert!(!format!("{tree:?}").contains(password));
    let mirror = web.accessibility_json();
    assert!(mirror.contains(r#""password":"new-password""#));
    assert!(!mirror.contains(password));
    assert!(!web.harness().texts().iter().any(|t| t.contains(password)));
    assert!(!web.harness().text(Ids::Password).contains(password));
    assert!(
        !web.harness()
            .text_inks()
            .iter()
            .any(|(t, _)| t.contains(password))
    );
    web.harness().click(Ids::Password);
    assert!(web.select_text(0, password.len()));
    assert_eq!(web.copy_text(), None);
    assert_eq!(web.cut_text(), None);
    let state = web.text_input_state().unwrap();
    assert_eq!(state.password, Some(PasswordKind::New));
    assert!(!format!("{state:?}").contains(password));
    web.paste("changed");
    web.key_down(
        Key::Char('z'),
        Modifiers {
            control: true,
            ..Default::default()
        },
    );
    assert_eq!(*output.borrow(), "changed");
}

fn inline_editor(use_async: bool) -> (WebApp, Rc<RefCell<Vec<String>>>) {
    let saved = Rc::new(RefCell::new(Vec::new()));
    let events = saved.clone();
    let mut web = WebApp::rx(460.0, 320.0, move |cx| {
        let events = events.clone();
        let name = cx.input(String::from("Sam"));
        let editor = Editable::new(
            name,
            Text::untranslated("Profile"),
            Text::untranslated("Save"),
            Text::untranslated("Cancel"),
        )
        .id(Ids::Profile)
        .validate(|v| {
            if v.is_empty() {
                Err(Text::untranslated("Required"))
            } else {
                Ok(())
            }
        })
        .on_commit(move |_, v| events.borrow_mut().push(v.to_string()))
        .commit_on_tab();
        let editor = if use_async {
            editor.save_with(|draft| async move {
                craft_ui::tasks::sleep(20.0).await;
                if draft == "taken" {
                    Err(Text::untranslated("Already used"))
                } else {
                    Ok(())
                }
            })
        } else {
            editor
        };
        column()
            .p_4()
            .child(editor)
            .child(Button::new(Text::untranslated("Other")))
            .into()
    });
    web.frame(16.0);
    web.harness().click(Role::Button.labeled("Sam"));
    web.frame(32.0);
    assert!(
        web.harness()
            .accessibility()
            .iter()
            .any(|n| n.role == Role::TextInput && n.name == "Profile" && n.focused)
    );
    (web, saved)
}

#[test]
fn editable_validates_and_restores_focus_on_commit_or_escape() {
    let (mut web, saved) = inline_editor(false);
    assert!(web.replace_text(0, 3, "", None));
    web.harness().press(Key::Tab);
    assert!(
        web.harness()
            .accessibility()
            .iter()
            .any(|n| n.invalid && n.focused && n.description.contains("Required"))
    );
    assert!(saved.borrow().is_empty());
    web.harness().type_text("Alex").press(Key::Escape);
    assert!(saved.borrow().is_empty());
    assert!(
        web.harness()
            .accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Sam")
    );
    web.harness().press(Key::Enter);
    assert!(web.replace_text(0, 3, "Mia", None));
    web.harness().press(Key::Enter);
    assert_eq!(*saved.borrow(), ["Mia"]);
    assert!(
        web.harness()
            .accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Mia")
    );
}

#[test]
fn editable_retries_async_failures_and_discards_pending_work_on_cancel() {
    let (mut web, saved) = inline_editor(true);
    assert!(web.replace_text(0, 3, "taken", None));
    web.harness().press(Key::Enter);
    web.frame(80.0);
    assert!(
        web.harness()
            .accessibility()
            .iter()
            .any(|n| n.invalid && n.description.contains("Already used"))
    );
    assert!(saved.borrow().is_empty());
    assert!(web.replace_text(0, 5, "Later", None));
    web.harness().press(Key::Enter).press(Key::Escape);
    web.frame(150.0);
    assert!(saved.borrow().is_empty());
    web.harness().click(Role::Button.labeled("Sam"));
    assert!(web.replace_text(0, 3, "New", None));
    web.harness().press(Key::Enter).press(Key::Enter);
    web.frame(230.0);
    assert_eq!(*saved.borrow(), ["New"]);
}

#[test]
fn edit_session_is_a_transaction() {
    let mut state = EditSession::new("start");
    state.draft.clear();
    assert!(state.changed());
    assert!(!state.validate(|_| Err(Text::untranslated("Missing"))));
    assert!(state.error.is_some());
    state.cancel();
    assert_eq!(state.draft, state.original());
    assert!(!state.changed() && state.error.is_none() && !state.saving);
}

#[test]
fn recordings_redact_individual_keys_composition_and_bulk_edits() {
    use craft_ui::input::{Host, Input, Recorder};
    let (mut web, _) = secret_field(false);
    assert_eq!(web.password_kind(), Some(PasswordKind::Current));
    let (_, trace) = craft_ui::trace::record(|| {
        web.harness().type_text("NEVER LOG").press(Key::Char('X'));
    });
    assert_eq!(trace.steps.len(), 2);
    assert!(trace.steps.iter().all(|step| step.name == "[redacted]"));
    let mut recorder = Recorder::new(web);
    recorder.send(Input::Compose("秘密".into())).unwrap();
    recorder.send(Input::Commit("秘密".into())).unwrap();
    recorder.send(Input::Paste("secret".into())).unwrap();
    recorder
        .send(Input::Press(Key::Char('Q'), Modifiers::default()))
        .unwrap();
    assert!(recorder.lines().is_empty());
    recorder.host().harness().click(Ids::Reveal);
    assert_eq!(recorder.host().password_kind(), None);
}

#[test]
fn editors_can_share_an_ancestor_and_move_on_valid_tab() {
    let visited = Rc::new(RefCell::new(Vec::new()));
    let directions = visited.clone();
    let mut web = WebApp::rx(480.0, 430.0, move |cx| {
        let mut group = column().id(Ids::Profile).gap_2();
        for initial in ["Sam", "Dana"] {
            let name = cx.input(String::from(initial));
            let directions = directions.clone();
            group = group.child(
                Editable::new(
                    name,
                    Text::untranslated("Profile"),
                    Text::untranslated("Save"),
                    Text::untranslated("Cancel"),
                )
                .on_tab(move |_, backwards| directions.borrow_mut().push(backwards)),
            );
        }
        group.into()
    });
    web.frame(16.0);
    web.harness()
        .click(Role::Button.labeled("Sam"))
        .press(Key::Tab);
    web.harness()
        .click(Role::Button.labeled("Dana"))
        .press_with(
            Key::Tab,
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        );
    assert_eq!(*visited.borrow(), [false, true]);
}

#[test]
fn trace_drops_rendered_glyphs_and_svg_while_password_is_visible() {
    let (mut web, _) = secret_field(false);
    web.paste("credential");
    let (_, trace) = craft_ui::trace::record_with(craft_ui::trace::Capture::svg(), || {
        web.harness().click(Ids::Reveal).click(Ids::Reveal);
    });
    let mut actions = trace.actions();
    let revealed = actions.next().unwrap().1;
    assert!(revealed.frame.ops.is_empty() && revealed.attachment.is_none());
    let masked = actions.next().unwrap().1;
    assert!(!masked.frame.ops.is_empty() && masked.attachment.is_some());
}
