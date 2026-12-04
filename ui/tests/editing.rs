//! Text input, selection, clipboard and input-method composition, through
//! the host API a browser drives.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::components::{TextInput, selectable_text};
use craft_ui::web::WebApp;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Name,
    Value,
}

impl Names<kind::Id> for Ids {}


/// A field over a cell starting at `initial`, the cell shown beside it
/// (read with [`value`]), and `outside` writing it from the host when set.
fn field(initial: &str, outside: HostCell<Option<String>>) -> WebApp {
    let initial = String::from(initial);
    WebApp::rx(400.0, 200.0, move |cx| {
        let value = cx.input(initial);
        cx.effect(move |cx| outside.get(cx), move |cx, set| if let Some(text) = set { cx[value] = text; });
        column().p_4()
            .child(TextInput::new(value).id(Ids::Name).placeholder(craft_ui::rx::Text::fixed("Your name")))
            .child(text(move |cx| format!("[{}]", cx[value])).id(Ids::Value))
            .into()
    })
}

/// The field's value now.
fn value(web: &mut WebApp) -> String {
    let shown = web.harness().text(Ids::Value);
    String::from(&shown[1..shown.len() - 1])
}

fn ctrl() -> Modifiers {
    Modifiers { control: true, ..Modifiers::default() }
}

fn shift() -> Modifiers {
    Modifiers { shift: true, ..Modifiers::default() }
}

#[test]
fn typing_editing_and_moving_the_caret() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("", outside.clone());
    web.frame(0.0);
    web.harness().click(Ids::Name);
    for c in "héllo".chars() {
        web.key_down(Key::Char(c), Modifiers::default());
    }
    assert_eq!(value(&mut web), "héllo");
    web.key_down(Key::Backspace, Modifiers::default());
    assert_eq!(value(&mut web), "héll");
    web.key_down(Key::Home, Modifiers::default());
    web.key_down(Key::Delete, Modifiers::default());
    assert_eq!(value(&mut web), "éll", "Delete at the start removes a whole character");
    web.key_down(Key::Right, Modifiers::default());
    web.key_down(Key::Char('X'), Modifiers::default());
    assert_eq!(value(&mut web), "éXll");
    web.key_down(Key::End, Modifiers::default());
    web.key_down(Key::Space, Modifiers::default());
    web.key_down(Key::Char('w'), Modifiers::default());
    assert_eq!(value(&mut web), "éXll w");
    }
}

#[test]
fn selection_copy_cut_and_paste() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("hello world", outside.clone());
    web.frame(0.0);
    web.harness().click(Ids::Name);
    web.key_down(Key::End, Modifiers::default());
    for _ in 0..5 {
        web.key_down(Key::Left, shift());
    }
    assert_eq!(web.copy_text().as_deref(), Some("world"));
    assert_eq!(web.cut_text().as_deref(), Some("world"));
    assert_eq!(value(&mut web), "hello ");
    web.paste("there");
    assert_eq!(value(&mut web), "hello there");
    web.key_down(Key::Char('a'), ctrl());
    assert_eq!(web.copy_text().as_deref(), Some("hello there"));
    web.key_down(Key::Char('Z'), Modifiers::default());
    assert_eq!(value(&mut web), "Z", "typing replaces the selection");
    }
}

#[test]
fn input_method_composition_shows_then_commits() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("a", outside.clone());
    web.frame(0.0);
    web.harness().click(Ids::Name);
    web.key_down(Key::End, Modifiers::default());
    let before = web.ime_rect().expect("a focused field has a caret");
    web.compose("にほ");
    assert_eq!(value(&mut web), "a", "composition is not yet text");
    assert!(web.harness().exists("aにほ"), "the composition shows at the caret");
    let during = web.ime_rect().unwrap();
    assert!(during.x > before.x, "the candidate window follows the composition");
    web.commit("日本");
    assert_eq!(value(&mut web), "a日本");
    assert!(!web.harness().exists("aにほ"));
    }
}

#[test]
fn a_press_places_the_caret_and_a_drag_selects() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("abcdefghij", outside.clone());
    web.frame(0.0);
    let text = web.harness().bounds("abcdefghij");
    // Where the glyphs end: the caret's place at End.
    web.harness().click(Ids::Name);
    web.key_down(Key::End, Modifiers::default());
    let end = web.ime_rect().unwrap().x;
    let y = text.y + text.height / 2.0;
    let (x0, x1) = (text.x + 0.5, text.x + (end - text.x) / 2.0);
    web.pointer_down(x0, y, MouseButton::Left, Modifiers::default());
    web.pointer_move(x1, y, Modifiers::default());
    web.pointer_up(x1, y, MouseButton::Left, Modifiers::default());
    let copied = web.copy_text().unwrap_or_default();
    assert!(copied.len() >= 4 && copied.len() <= 6 && "abcdefghij".starts_with(&copied), "dragged over half: {copied:?}");
    }
}

#[test]
fn the_field_is_a_named_textbox() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("", outside.clone());
    web.frame(0.0);
    let tree = web.harness().accessibility();
    assert!(tree.iter().any(|n| n.role == Role::TextInput && n.name == "Your name" && n.focusable), "{tree:#?}");
    }
}

#[test]
fn static_text_selects_and_copies() {
    let mut web = WebApp::rx(400.0, 200.0, |_| column().p_4().child(selectable_text(craft_ui::rx::Text::fixed("Read me, then copy me."))).into());
    web.frame(0.0);
    let text = web.harness().bounds("Read me, then copy me.");
    let y = text.y + text.height / 2.0;
    web.pointer_down(text.x + 0.5, y, MouseButton::Left, Modifiers::default());
    web.pointer_move(text.x + text.width - 0.5, y, Modifiers::default());
    web.pointer_up(text.x + text.width - 0.5, y, MouseButton::Left, Modifiers::default());
    assert_eq!(web.copy_text().as_deref(), Some("Read me, then copy me."));
    web.paste("ignored");
    assert!(web.harness().exists("Read me, then copy me."), "selectable text is read-only");
}

/// The caret is drawn where the text system places it: at the end of the
/// typed text, inside the field's padding.
#[test]
fn the_caret_is_drawn_at_the_caret() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("", outside.clone());
        web.frame(0.0);
        web.harness().click(Ids::Name);
        web.harness().type_text("Infra");
        let caret = web.ime_rect().expect("a focused field has a caret");
        let drawn = format!("{:?}", web.harness().paint().ops);
        let at = format!("x: {:?}, y: {:?}, width: 1.0", caret.x, caret.y);
        assert!(drawn.contains(&at), "no 1px caret drawn at {caret:?}");
    }
}

/// A value replaced from outside (a form clearing its field on submit)
/// moves the caret with it: the caret never points past the text, and
/// typing continues from where the caret shows.
#[test]
fn clearing_the_value_from_outside_resets_the_caret() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("", outside.clone());
        web.frame(0.0);
        web.harness().click(Ids::Name);
        let empty = web.ime_rect().expect("a caret").x;
        web.harness().type_text("Ship it");
        assert!(web.ime_rect().unwrap().x > empty);
        outside.set(Some(String::new()));
        settle();
        assert_eq!(web.ime_rect().unwrap().x, empty, "the caret is back at the start of the empty field");
        web.harness().type_text("ab");
        assert_eq!(value(&mut web), "ab");
        web.key_down(Key::Char('c'), Modifiers::default());
        assert_eq!(value(&mut web), "abc", "typing continues at the caret");
        let drawn = format!("{:?}", web.harness().paint().ops);
        let caret = web.ime_rect().unwrap();
        assert!(caret.x > empty && drawn.contains(&format!("x: {:?}, y: {:?}, width: 1.0", caret.x, caret.y)), "the caret is drawn after the text");
    }
}
